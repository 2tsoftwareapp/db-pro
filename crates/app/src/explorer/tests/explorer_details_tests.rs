use super::*;
use crate::UiTableColumn;

#[test]
fn mysql_mutation_templates_quote_table_columns_and_primary_key() {
    let info = UiTableInfo {
        schema: "sales".into(),
        name: "order`items".into(),
        row_count: None,
        columns: vec![
            UiTableColumn {
                name: "order".into(),
                data_type: "int".into(),
                is_primary_key: true,
                ..Default::default()
            },
            UiTableColumn {
                name: "unit`price".into(),
                ..Default::default()
            },
        ],
        primary_key: Some(vec!["order".into()]),
        indexes: vec![],
        foreign_keys: vec![],
        check_constraints: vec![],
        dependencies: vec![],
    };
    let driver = DriverType::Mysql;
    assert_eq!(
        build_insert_query(driver, &info.schema, &info.name, Some(&info)),
        "INSERT INTO `sales`.`order``items` (`order`, `unit``price`)\nVALUES (DEFAULT, DEFAULT);"
    );
    assert_eq!(
        build_update_query(driver, &info.schema, &info.name, Some(&info)),
        "UPDATE `sales`.`order``items`\nSET\n    `unit``price` = DEFAULT\nWHERE `order` = 1;"
    );
    assert_eq!(
        build_delete_query(driver, &info.schema, &info.name, Some(&info)),
        "DELETE FROM `sales`.`order``items`\nWHERE `order` = 1;"
    );
    assert_eq!(
        build_delete_query(driver, &info.schema, &info.name, None),
        "DELETE FROM `sales`.`order``items`\nWHERE /* TODO: add WHERE conditions */ 1 = 0;"
    );
}
