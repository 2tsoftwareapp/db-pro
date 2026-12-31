use super::super::sidebar_fixture::table;
use super::*;

#[test]
fn table_count_respects_the_display_mode_and_missing_estimates() {
    let mut table = table("main", "orders", &["id", "status"]);
    assert_eq!(table_count(&table, SidebarObjectInfoMode::RowCount), None);
    assert_eq!(
        table_count(&table, SidebarObjectInfoMode::ColumnCount).as_deref(),
        Some("2 cols")
    );

    table.row_count = Some(1_200);
    assert_eq!(
        table_count(&table, SidebarObjectInfoMode::RowCount).as_deref(),
        Some("1.2k")
    );
    assert_eq!(
        table_count(&table, SidebarObjectInfoMode::ColumnCount).as_deref(),
        Some("2 cols")
    );
    assert_eq!(table_count(&table, SidebarObjectInfoMode::Hidden), None);

    table.row_count = Some(0);
    assert_eq!(
        table_count(&table, SidebarObjectInfoMode::RowCount).as_deref(),
        Some("0")
    );
}

#[test]
fn column_type_omits_nullable_suffix_for_primary_keys() {
    let mut column = UiSchemaColumn {
        name: "id".into(),
        data_type: "INTEGER".into(),
        nullable: true,
        is_primary_key: true,
    };
    assert_eq!(column_type_label(&column), "INTEGER");

    column.is_primary_key = false;
    assert_eq!(column_type_label(&column), "INTEGER?");

    column.nullable = false;
    assert_eq!(column_type_label(&column), "INTEGER");
}
