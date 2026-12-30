use super::*;

fn total_key(
    connection_id: &str,
    schema: &str,
    table: &str,
    condition: Option<db_pro_protocol::UiRowCondition>,
) -> TableDataTotalKey {
    TableDataTotalKey {
        connection_id: connection_id.to_owned(),
        schema: schema.to_owned(),
        table: table.to_owned(),
        condition,
    }
}

#[test]
fn reuses_total_only_for_the_same_connection_table_and_condition() {
    let condition = Some(db_pro_protocol::UiRowCondition::IsNull(
        db_pro_protocol::UiConditionColumn {
            name: "status".to_owned(),
            data_type: "text".to_owned(),
        },
    ));
    let cached_key = total_key("conn-a", "public", "orders", condition.clone());
    let cached = Some((cached_key, 42));

    assert_eq!(
        reusable_table_total(None, &total_key("conn-a", "public", "orders", condition.clone())),
        None
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-a", "public", "orders", condition)),
        Some(42)
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-b", "public", "orders", None)),
        None
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-a", "other", "orders", None)),
        None
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-a", "public", "customers", None)),
        None
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-a", "public", "orders", None)),
        None
    );
}

#[test]
fn filtered_preview_indices_preserve_source_rows_for_record_and_copy() {
    let result = UiQueryResult {
        columns: vec![],
        rows: vec![
            vec![db_pro_protocol::UiCell::Text("hidden".to_owned())],
            vec![db_pro_protocol::UiCell::Text("match one".to_owned())],
            vec![db_pro_protocol::UiCell::Text("hidden".to_owned())],
            vec![db_pro_protocol::UiCell::Text("match two".to_owned())],
        ],
        row_count: 4,
        duration_ms: 0,
    };

    assert_eq!(filtered_preview_indices(&result, "match"), vec![1, 3]);
    assert_eq!(filtered_preview_indices(&result, ""), vec![0, 1, 2, 3]);
}
