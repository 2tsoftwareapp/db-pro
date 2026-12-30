use db_pro_core::domain::connection::DriverType;

use super::super::statement_sections::statement_sections;
use super::*;

fn numbers(sql: &str, current: usize) -> Vec<usize> {
    let lenses = statement_sections(sql, Some(DriverType::Postgres))
        .into_iter()
        .map(|section| Lens {
            run: None,
            current: section.number == current,
            section,
        })
        .collect();
    lenses_by_row(lenses).iter().map(|lens| lens.section.number).collect()
}

#[test]
fn every_statement_on_its_own_row_has_controls() {
    assert_eq!(numbers("SELECT 1;\nSELECT 2;\n\nSELECT 3;", 2), [1, 2, 3]);
}

#[test]
fn a_shared_row_shows_the_current_statement() {
    let sql = "SELECT 1; SELECT 2; SELECT 3;\nSELECT 4;";
    assert_eq!(numbers(sql, 2), [2, 4]);
    assert_eq!(numbers(sql, 4), [1, 4]);
}

#[test]
fn lens_gutter_stays_outside_sql_viewport_at_1280_by_800() {
    let layout = Bounds::new(point(px(280.), px(160.)), size(px(1000.), px(640.)));
    let viewport = Bounds::new(layout.origin, size(layout.size.width - LENS_GUTTER_WIDTH, px(220.)));
    let gutter = lens_gutter_bounds(layout, viewport);
    assert_eq!(gutter.left(), viewport.right());
    assert_eq!(gutter.right(), layout.right());
    assert_eq!(gutter.size.height, viewport.size.height);
    assert!(gutter.size.width > px(100.));
}
