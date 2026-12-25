use super::*;

fn pages(offset: u64, total_rows: u64) -> TablePages {
    TablePages {
        offset,
        page_size: 50,
        total_rows,
    }
}

#[test]
fn moves_stop_at_both_ends() {
    let first = pages(0, 120);
    assert_eq!(first.count(), 3);
    assert_eq!(first.target(PageMove::First), None);
    assert_eq!(first.target(PageMove::Previous), None);
    assert_eq!(first.target(PageMove::Next), Some(50));
    assert_eq!(first.target(PageMove::Last), Some(100));
    let last = pages(100, 120);
    assert_eq!(last.target(PageMove::Next), None);
    assert_eq!(last.target(PageMove::Previous), Some(50));
    assert_eq!(last.target(PageMove::First), Some(0));
}

#[test]
fn an_exact_or_empty_table_has_no_page_too_many() {
    assert_eq!(pages(0, 100).count(), 2);
    assert_eq!(pages(0, 0).count(), 1);
    assert_eq!(pages(0, 0).target(PageMove::Last), None);
}

#[test]
fn changing_the_page_size_keeps_the_first_row_on_the_page() {
    assert_eq!(pages(150, 1000).resized(100), 100);
    assert_eq!(pages(150, 1000).resized(25), 150);
}

#[test]
fn the_summary_counts_rows_from_the_start_of_the_table() {
    assert_eq!(rows_summary(pages(50, 14_820), 50, 50), "Showing 51–100 of 14,820 rows");
    assert_eq!(
        rows_summary(pages(0, 12), 12, 3),
        "Showing 1–12 of 12 rows · 3 match on this page"
    );
    assert_eq!(rows_summary(pages(0, 1), 1, 1), "Showing 1–1 of 1 row");
    assert_eq!(rows_summary(pages(0, 0), 0, 0), "No rows");
}

#[test]
fn large_numbers_are_grouped() {
    assert_eq!(grouped(7), "7");
    assert_eq!(grouped(1_000), "1,000");
    assert_eq!(grouped(1_234_567), "1,234,567");
}
