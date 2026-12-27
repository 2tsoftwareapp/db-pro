use super::*;
use db_pro_protocol::{UiCell, UiColumn, UiQueryResult};

#[test]
fn parse_csv_basic_rows() {
    let rows = parse_csv("a,b\n1,2\n").expect("parses");
    assert_eq!(
        rows,
        vec![
            vec!["a".to_owned(), "b".to_owned()],
            vec!["1".to_owned(), "2".to_owned()]
        ]
    );
}

#[test]
fn parse_csv_quoted_fields_with_commas_and_escapes() {
    let rows = parse_csv("\"a,b\",\"he said \"\"hi\"\"\"\n").expect("parses");
    assert_eq!(rows, vec![vec!["a,b".to_owned(), "he said \"hi\"".to_owned()]]);
}

#[test]
fn parse_csv_crlf_endings() {
    let rows = parse_csv("a,b\r\n1,2\r\n").expect("parses");
    assert_eq!(rows.len(), 2);
}

#[test]
fn parse_csv_unterminated_quote_fails() {
    assert!(parse_csv("\"open").is_err());
}

#[test]
fn parse_csv_single_empty_quoted_field() {
    let rows = parse_csv("\"\"").expect("parses");
    assert_eq!(rows, vec![vec![String::new()]]);
}

#[test]
fn import_sql_quotes_identifiers_and_literals() {
    let columns = vec!["id".to_owned(), "name".to_owned()];
    let rows = vec![vec!["1".to_owned(), "o'brien".to_owned()]];
    let sql = build_import_insert_sql("public", "users", &columns, &rows).expect("builds");
    assert!(sql.contains("INSERT INTO \"public\".\"users\" (\"id\", \"name\") VALUES ('1', 'o''brien');"));
    // The runtime wraps a mutating batch itself and refuses explicit transaction control.
    assert!(!sql.contains("BEGIN;"));
    assert!(!sql.contains("COMMIT;"));
}

#[test]
fn import_sql_null_token_stays_unquoted() {
    let columns = vec!["id".to_owned()];
    let rows = vec![vec!["NULL".to_owned()]];
    let sql = build_import_insert_sql("", "t", &columns, &rows).expect("builds");
    assert!(sql.contains("VALUES (NULL);"));
}

#[test]
fn import_sql_rejects_width_mismatch() {
    let columns = vec!["a".to_owned(), "b".to_owned()];
    let rows = vec![vec!["1".to_owned()]];
    assert!(build_import_insert_sql("", "t", &columns, &rows).is_err());
}

#[test]
fn csv_render_quotes_fields_with_commas() {
    let result = UiQueryResult {
        columns: vec![UiColumn {
            name: "name".to_owned(),
            data_type: "text".to_owned(),
            nullable: true,
        }],
        rows: vec![vec![UiCell::Text("a,b".to_owned())]],
        row_count: 1,
        duration_ms: 1,
    };
    let (text, truncated) = render_export(&result, true);
    assert!(!truncated);
    assert!(text.contains("\"a,b\""));
}

#[test]
fn jsonl_render_escapes_strings() {
    let result = UiQueryResult {
        columns: vec![
            UiColumn {
                name: "n".to_owned(),
                data_type: "int".to_owned(),
                nullable: true,
            },
            UiColumn {
                name: "t".to_owned(),
                data_type: "text".to_owned(),
                nullable: true,
            },
        ],
        rows: vec![vec![UiCell::Number("42".to_owned()), UiCell::Text("a\"b".to_owned())]],
        row_count: 1,
        duration_ms: 1,
    };
    let (text, _) = render_export(&result, false);
    assert_eq!(text, "{\"n\":42,\"t\":\"a\\\"b\"}\n");
}

#[test]
fn jsonl_render_null_and_boolean() {
    let result = UiQueryResult {
        columns: vec![
            UiColumn {
                name: "a".to_owned(),
                data_type: "int".to_owned(),
                nullable: true,
            },
            UiColumn {
                name: "b".to_owned(),
                data_type: "bool".to_owned(),
                nullable: true,
            },
        ],
        rows: vec![vec![UiCell::Null, UiCell::Boolean(true)]],
        row_count: 1,
        duration_ms: 1,
    };
    let (text, _) = render_export(&result, false);
    assert_eq!(text, "{\"a\":null,\"b\":true}\n");
}

#[test]
fn csv_export_does_not_emit_spreadsheet_formulas() {
    assert_eq!(csv_field("=1+1"), "'=1+1");
    assert_eq!(csv_field("-42"), "-42");
}

fn orders_detail() -> UiTableSummary {
    UiTableSummary {
        schema: "public".to_owned(),
        name: "orders".to_owned(),
        row_count: None,
        columns: vec![
            db_pro_protocol::UiSchemaColumn {
                name: "id".to_owned(),
                data_type: "integer".to_owned(),
                nullable: false,
                is_primary_key: true,
            },
            db_pro_protocol::UiSchemaColumn {
                name: "total_cents".to_owned(),
                data_type: "integer".to_owned(),
                nullable: false,
                is_primary_key: false,
            },
            db_pro_protocol::UiSchemaColumn {
                name: "note".to_owned(),
                data_type: "text".to_owned(),
                nullable: true,
                is_primary_key: false,
            },
        ],
        foreign_keys: Vec::new(),
    }
}

#[test]
fn mapping_auto_matches_by_case_insensitive_name() {
    let columns = vec!["ID".to_owned(), "total_cents".to_owned(), "extra_col".to_owned()];
    let sample = vec!["1".to_owned(), "500".to_owned(), "x".to_owned()];
    let mapping = build_mapping(&columns, Some(&sample), &orders_detail());
    assert_eq!(mapping[0].matched_target.as_deref(), Some("id"));
    assert!(!mapping[0].ignored);
    assert_eq!(mapping[1].matched_target.as_deref(), Some("total_cents"));
    // No column named `extra_col` on the target table — starts ignored.
    assert_eq!(mapping[2].matched_target, None);
    assert!(mapping[2].ignored);
}

#[test]
fn mapping_status_flags_type_mismatch() {
    let detail = orders_detail();
    let entry = MappingEntry {
        source: "order_total_raw".to_owned(),
        sample: "$1,240.50".to_owned(),
        matched_target: Some("total_cents".to_owned()),
        ignored: false,
    };
    assert!(matches!(mapping_status(&entry, &detail), MappingStatus::TypeError(_)));
}

#[test]
fn mapping_status_flags_empty_value_into_not_null_column() {
    let detail = orders_detail();
    let entry = MappingEntry {
        source: "id".to_owned(),
        sample: String::new(),
        matched_target: Some("id".to_owned()),
        ignored: false,
    };
    assert!(matches!(mapping_status(&entry, &detail), MappingStatus::NullError(_)));
}

#[test]
fn mapping_status_allows_empty_value_into_nullable_column() {
    let detail = orders_detail();
    let entry = MappingEntry {
        source: "note".to_owned(),
        sample: String::new(),
        matched_target: Some("note".to_owned()),
        ignored: false,
    };
    assert_eq!(mapping_status(&entry, &detail), MappingStatus::Mapped);
}

#[test]
fn mapping_status_is_ignored_without_a_toggle() {
    let detail = orders_detail();
    let entry = MappingEntry {
        source: "extra_col".to_owned(),
        sample: "x".to_owned(),
        matched_target: None,
        ignored: true,
    };
    assert_eq!(mapping_status(&entry, &detail), MappingStatus::Ignored);
}

#[test]
fn project_mapped_rows_drops_ignored_columns() {
    let mapping = vec![
        MappingEntry {
            source: "id".to_owned(),
            sample: "1".to_owned(),
            matched_target: Some("id".to_owned()),
            ignored: false,
        },
        MappingEntry {
            source: "extra_col".to_owned(),
            sample: "x".to_owned(),
            matched_target: None,
            ignored: true,
        },
        MappingEntry {
            source: "total_cents".to_owned(),
            sample: "500".to_owned(),
            matched_target: Some("total_cents".to_owned()),
            ignored: false,
        },
    ];
    let rows = vec![vec!["1".to_owned(), "x".to_owned(), "500".to_owned()]];
    let (targets, projected) = project_mapped_rows(&mapping, &rows);
    assert_eq!(targets, vec!["id".to_owned(), "total_cents".to_owned()]);
    assert_eq!(projected, vec![vec!["1".to_owned(), "500".to_owned()]]);
}

#[test]
fn project_mapped_rows_keeps_targets_and_projected_rows_the_same_length_even_for_a_non_ignored_entry_with_no_target() {
    // Not reachable through the normal UI flow (build_mapping always sets
    // `ignored = matched_target.is_none()`), but the invariant must hold for
    // any caller that constructs a MappingEntry directly.
    let mapping = vec![
        MappingEntry {
            source: "id".to_owned(),
            sample: "1".to_owned(),
            matched_target: Some("id".to_owned()),
            ignored: false,
        },
        MappingEntry {
            source: "unmapped".to_owned(),
            sample: "x".to_owned(),
            matched_target: None,
            ignored: false,
        },
    ];
    let rows = vec![vec!["1".to_owned(), "x".to_owned()]];
    let (targets, projected) = project_mapped_rows(&mapping, &rows);
    assert_eq!(targets.len(), projected[0].len());
    assert_eq!(targets, vec!["id".to_owned()]);
    assert_eq!(projected, vec![vec!["1".to_owned()]]);
}

#[test]
fn type_mismatch_does_not_misfire_on_interval_or_point_types() {
    assert_eq!(type_mismatch("interval", "1 day"), None);
    assert_eq!(type_mismatch("point", "(1,2)"), None);
}

#[test]
fn type_mismatch_rejects_a_fraction_for_an_integer_column() {
    assert!(type_mismatch("integer", "1.5").is_some());
    assert!(type_mismatch("integer", "42").is_none());
}

#[test]
fn type_mismatch_rejects_non_finite_values_for_a_floating_point_column() {
    assert!(type_mismatch("numeric", "NaN").is_some());
    assert!(type_mismatch("numeric", "inf").is_some());
    assert!(type_mismatch("numeric", "1.5").is_none());
}

#[test]
fn mapping_status_allows_an_empty_sample_into_a_not_null_text_column() {
    let detail = orders_detail();
    let entry = MappingEntry {
        source: "note".to_owned(),
        sample: String::new(),
        matched_target: Some("note".to_owned()),
        ignored: false,
    };
    // `note` is nullable in this fixture; confirm a NOT NULL text column
    // separately below using a column built just for this case.
    assert_eq!(mapping_status(&entry, &detail), MappingStatus::Mapped);

    let mut not_null_text_detail = detail;
    not_null_text_detail.columns[2].nullable = false;
    assert_eq!(
        mapping_status(&entry, &not_null_text_detail),
        MappingStatus::Mapped,
        "an empty string writes as '' for a text column, which a NOT NULL text column accepts"
    );
}

#[test]
fn mapping_status_still_flags_the_explicit_null_token_for_a_not_null_text_column() {
    let mut detail = orders_detail();
    detail.columns[2].nullable = false;
    let entry = MappingEntry {
        source: "note".to_owned(),
        sample: "NULL".to_owned(),
        matched_target: Some("note".to_owned()),
        ignored: false,
    };
    assert!(matches!(mapping_status(&entry, &detail), MappingStatus::NullError(_)));
}

#[test]
fn mapping_statuses_flags_two_entries_that_map_to_the_same_target() {
    let detail = orders_detail();
    let mapping = vec![
        MappingEntry {
            source: "total_cents_a".to_owned(),
            sample: "100".to_owned(),
            matched_target: Some("total_cents".to_owned()),
            ignored: false,
        },
        MappingEntry {
            source: "total_cents_b".to_owned(),
            sample: "200".to_owned(),
            matched_target: Some("total_cents".to_owned()),
            ignored: false,
        },
    ];
    let statuses = mapping_statuses(&mapping, &detail);
    assert!(matches!(statuses[0], MappingStatus::DuplicateTarget(_)));
    assert!(matches!(statuses[1], MappingStatus::DuplicateTarget(_)));
}

#[test]
fn mapping_statuses_does_not_flag_a_duplicate_target_that_is_ignored() {
    let detail = orders_detail();
    let mapping = vec![
        MappingEntry {
            source: "total_cents_a".to_owned(),
            sample: "100".to_owned(),
            matched_target: Some("total_cents".to_owned()),
            ignored: false,
        },
        MappingEntry {
            source: "total_cents_b".to_owned(),
            sample: "200".to_owned(),
            matched_target: Some("total_cents".to_owned()),
            ignored: true,
        },
    ];
    let statuses = mapping_statuses(&mapping, &detail);
    assert_eq!(statuses[0], MappingStatus::Mapped);
    assert_eq!(statuses[1], MappingStatus::Ignored);
}

#[test]
fn validate_widths_rejects_ragged_rows() {
    let columns = vec!["a".to_owned(), "b".to_owned()];
    let rows = vec![vec!["1".to_owned(), "2".to_owned()], vec!["3".to_owned()]];
    assert!(validate_widths(&columns, &rows).is_err());
}

#[test]
fn synthetic_sql_carries_no_transaction_control() {
    let plan = db_pro_core::domain::synthetic_data::SyntheticPlan {
        schema: "main".to_owned(),
        table: "t".to_owned(),
        columns: vec![db_pro_core::domain::synthetic_data::ColumnSpec {
            name: "id".to_owned(),
            data_type: "integer".to_owned(),
            nullable: false,
            is_primary_key: true,
            generator: db_pro_core::domain::synthetic_data::infer_generator("integer"),
            fk_values: Vec::new(),
        }],
        row_count: 2,
        seed: 1,
        null_rate_pct: 0,
    };
    let (sql, rows) = build_synthetic_insert_sql(&plan).expect("builds");
    assert_eq!(rows, 2);
    assert_eq!(sql.matches("INSERT INTO").count(), 2);
    assert!(!sql.contains("BEGIN;"));
    assert!(!sql.contains("COMMIT;"));
}

#[test]
fn dialect_numeric_type_names_are_validated() {
    for data_type in [
        "tinyint",
        "mediumint",
        "int unsigned",
        "int(10) unsigned",
        "bigint unsigned",
        "double",
        "double unsigned",
    ] {
        assert!(type_mismatch(data_type, "abc").is_some(), "{data_type}");
        assert!(type_mismatch(data_type, "7").is_none(), "{data_type}");
    }
    assert!(type_mismatch("bigint unsigned", "18446744073709551615").is_none());
    assert!(type_mismatch("int unsigned", "-1").is_some());
}

#[test]
fn an_unsigned_floating_column_refuses_a_negative_value() {
    for data_type in ["double unsigned", "decimal(10,2) unsigned", "float unsigned"] {
        assert!(type_mismatch(data_type, "-1.5").is_some(), "{data_type}");
        assert!(type_mismatch(data_type, "1.5").is_none(), "{data_type}");
    }
    assert!(type_mismatch("double", "-1.5").is_none());
}

/// `-0` is zero, which an unsigned column holds.
#[test]
fn an_unsigned_column_takes_negative_zero() {
    for value in ["-0", "-0.0"] {
        assert!(type_mismatch("decimal unsigned", value).is_none(), "{value}");
    }
}
