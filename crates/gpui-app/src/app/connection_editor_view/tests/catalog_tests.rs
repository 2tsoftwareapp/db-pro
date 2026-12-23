use super::*;

fn drivers(group: DriverGroup, query: &str) -> Vec<UiDriver> {
    matching_drivers(group, query)
        .into_iter()
        .map(|(_, driver)| driver)
        .collect()
}

#[test]
fn groups_split_document_databases_from_sql_ones() {
    assert_eq!(drivers(DriverGroup::All, "").len(), DIALOG_DRIVERS.len());
    assert_eq!(drivers(DriverGroup::NoSql, ""), [UiDriver::MongoDb]);
    assert!(!drivers(DriverGroup::Sql, "").contains(&UiDriver::MongoDb));
}

#[test]
fn search_ignores_case_and_stays_inside_the_group() {
    assert_eq!(drivers(DriverGroup::All, " maria "), [UiDriver::Mysql]);
    assert!(drivers(DriverGroup::Sql, "mongo").is_empty());
}
