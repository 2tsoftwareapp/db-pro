use super::*;

const SCRIPT: &str =
    "-- 1. first\nSELECT 1;\n\n-- far away\n\n-- 2. second\n-- more\nSELECT\n  2; -- trailing\nSELECT 1;";

fn sections(sql: &str) -> Vec<StatementSection> {
    statement_sections(sql, Some(DriverType::Postgres))
}

#[test]
fn sections_take_the_comments_directly_above_them() {
    let sections = sections(SCRIPT);
    let rows = sections.iter().map(|section| section.rows.clone()).collect::<Vec<_>>();
    assert_eq!(rows, [0..2, 5..9, 9..10]);
    assert_eq!(
        sections.iter().map(|section| section.number).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(&SCRIPT[sections[1].range.clone()], "SELECT\n  2");
}

#[test]
fn identical_statements_keep_separate_outcomes() {
    let sections = sections(SCRIPT);
    assert_ne!(sections[0].key, sections[2].key);
    let mut runs = StatementRuns::default();
    runs.set(&sections[2], StatementRun::Failed { line: Some(10) });
    assert_eq!(runs.get(&sections[0].key), None);
}

#[test]
fn the_cursor_selects_the_covering_or_preceding_section() {
    let sections = sections(SCRIPT);
    let at = |needle: &str| section_at(&sections, SCRIPT.find(needle).unwrap()).unwrap().number;
    assert_eq!(at("-- 1."), 1);
    assert_eq!(at("-- far"), 1);
    assert_eq!(at("  2;"), 2);
    assert_eq!(section_at(&sections, SCRIPT.len()).unwrap().number, 3);
    assert!(section_at(&[], 0).is_none());
}

#[test]
fn a_partial_selection_owns_no_section() {
    let sections = sections("SELECT 1 + 1; SELECT 2");
    assert!(sections_in(&sections, &(0..8)).is_empty());
    assert_eq!(sections_in(&sections, &(13..22))[0].number, 2);
}

#[test]
fn progress_moves_through_the_script_in_order() {
    let targets = sections("SELECT 1; SELECT 2; SELECT 3");
    let start = Instant::now();
    let mut runs = StatementRuns::default();
    runs.begin(&targets, start);
    assert_eq!(runs.running_index(&targets), Some(0));
    assert_eq!(runs.get(&targets[2].key), Some(StatementRun::Queued));

    let later = start + Duration::from_millis(30);
    runs.advance(&targets, 1, later);
    assert_eq!(
        runs.get(&targets[0].key),
        Some(StatementRun::Done {
            elapsed: Duration::from_millis(30),
            rows: None,
        })
    );
    assert_eq!(runs.running_index(&targets), Some(1));

    // A repeated report must not restart the clock.
    runs.advance(&targets, 1, later + Duration::from_millis(5));
    assert_eq!(runs.get(&targets[1].key), Some(StatementRun::Running { since: later }));

    runs.drop_unfinished(&targets);
    assert_eq!(runs.get(&targets[1].key), None);
    assert!(matches!(runs.get(&targets[0].key), Some(StatementRun::Done { .. })));
}

#[test]
fn editing_a_statement_forgets_its_outcome_only() {
    let before = sections("SELECT 1; SELECT 2");
    let mut runs = StatementRuns::default();
    for section in &before {
        runs.set(section, StatementRun::Failed { line: None });
    }
    let after = sections("SELECT 1; SELECT 20");
    runs.retain_sections(&after);
    assert!(runs.get(&after[0].key).is_some());
    assert!(runs.get(&after[1].key).is_none());
    assert!(runs.get(&before[1].key).is_none());
}

#[test]
fn document_databases_have_no_sql_sections() {
    assert!(statement_sections("db.find()", Some(DriverType::MongoDb)).is_empty());
    assert!(statement_sections("SELECT 1", None).is_empty());
}

#[test]
fn elapsed_time_uses_one_unit_that_fits() {
    assert_eq!(format_elapsed(Duration::ZERO), "<1 ms");
    assert_eq!(format_elapsed(Duration::from_millis(14)), "14 ms");
    assert_eq!(format_elapsed(Duration::from_millis(1_449)), "1.4 s");
    assert_eq!(format_elapsed(Duration::from_millis(125_000)), "2 m 05 s");
}

#[test]
fn only_the_direct_heading_supplies_a_result_title_even_for_single_runs() {
    let script =
        "-- title: Khách hàng\r\n  SELECT * FROM customers;\n-- title: Ignore\n\nSELECT 1;\n-- title:    \nSELECT 2;";
    let items = sections(script);
    assert_eq!(items[0].title.as_deref(), Some("Khách hàng"));
    assert_eq!(items[1].title, None);
    assert_eq!(items[2].title, None);
    assert_eq!(sections_in(&items, &items[0].range)[0].title, items[0].title);
    assert_eq!(items[0].text(), "SELECT * FROM customers");
}
