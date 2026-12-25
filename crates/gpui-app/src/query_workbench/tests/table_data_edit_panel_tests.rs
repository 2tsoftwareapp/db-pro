use super::super::tests::two_rows;
use super::*;

fn column(name: &str) -> UiTableColumn {
    UiTableColumn {
        name: name.to_owned(),
        data_type: "integer".to_owned(),
        ..Default::default()
    }
}

#[test]
fn generated_rows_leave_out_what_the_database_fills_in() {
    assert!(batch_column(&column("total")));
    assert!(!batch_column(&UiTableColumn {
        is_identity: true,
        ..column("id")
    }));
    assert!(!batch_column(&UiTableColumn {
        is_generated: true,
        ..column("sum")
    }));
    let serial = UiTableColumn {
        is_primary_key: true,
        default: Some("nextval('ids')".to_owned()),
        ..column("id")
    };
    assert!(!batch_column(&serial));
    let row_id = UiTableColumn {
        nullable: true,
        default: None,
        ..serial.clone()
    };
    assert!(!batch_column(&row_id));
    assert!(batch_column(&UiTableColumn {
        data_type: "text".to_owned(),
        ..row_id
    }));
    // Without a default nobody else would number the row.
    assert!(batch_column(&UiTableColumn {
        default: None,
        ..serial
    }));
}

#[test]
fn a_foreign_key_column_names_what_it_points_at() {
    let (_, mut info) = two_rows();
    info.foreign_keys = vec![db_pro_protocol::UiTableForeignKey {
        name: "items_owner_fkey".to_owned(),
        from_columns: vec!["region".to_owned(), "owner_id".to_owned()],
        to_schema: "public".to_owned(),
        to_table: "owners".to_owned(),
        to_columns: vec!["region".to_owned(), "id".to_owned()],
        on_update: String::new(),
        on_delete: String::new(),
        match_option: String::new(),
        deferrable: false,
        initially_deferred: false,
    }];
    let described = fill_column(&column("owner_id"), &info);
    assert_eq!(described.references.as_deref(), Some("public.owners(id)"));
    assert_eq!(fill_column(&column("total"), &info).references, None);
}

#[test]
fn example_rows_skip_binary_and_empty_values_and_are_cut_short() {
    let (mut result, _) = two_rows();
    result.rows[0][1] = UiCell::Text("x".repeat(EXAMPLE_CHARS + 50));
    result.rows[1][1] = UiCell::Bytes("0102".to_owned());
    result.rows.push(vec![UiCell::Number("9".to_owned()), UiCell::Null]);

    let rows = example_rows(&result, &[0, 1, 2, 40]);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0][1].1.len(), EXAMPLE_CHARS);
    assert_eq!(rows[1], [("id".to_owned(), "8".to_owned())]);
    assert_eq!(rows[2], [("id".to_owned(), "9".to_owned())]);
}

#[test]
fn no_more_example_rows_are_sent_than_the_note_says() {
    let (mut result, _) = two_rows();
    result.rows = vec![result.rows[0].clone(); EXAMPLE_ROWS + 3];
    let every_row: Vec<usize> = (0..result.rows.len()).collect();
    assert_eq!(example_rows(&result, &every_row).len(), EXAMPLE_ROWS);
}
