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

#[test]
fn grouped_order_matches_the_sql_then_nosql_rendering() {
    // render_driver_groups renders SQL rows, then NoSQL rows (headings in that
    // order); grouped_matching_drivers must index the cursor the same way so
    // Enter never picks a different row than the one shown highlighted.
    let grouped: Vec<UiDriver> = grouped_matching_drivers(DriverGroup::All, "")
        .into_iter()
        .map(|(_, driver)| driver)
        .collect();
    assert_eq!(grouped.last(), Some(&UiDriver::MongoDb));
    assert_eq!(grouped.iter().filter(|d| **d == UiDriver::MongoDb).count(), 1);
    assert_eq!(grouped.len(), DIALOG_DRIVERS.len());
}

#[test]
fn welcome_cards_match_all_selectable_drivers_including_duckdb() {
    let cards = crate::app::connection_editor_view::DIALOG_DRIVERS;
    let selectable = drivers(DriverGroup::All, "");
    assert!(selectable.contains(&UiDriver::DuckDb));
    assert_eq!(cards.map(|(_, driver)| driver).as_slice(), selectable);
}
