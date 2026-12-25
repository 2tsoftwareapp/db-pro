use super::*;

fn pages(page: usize, page_size: usize) -> ResultPages {
    ResultPages { page, page_size }
}

#[test]
fn a_page_is_as_long_as_the_row_limit() {
    assert_eq!(ResultPages::new(Some(200)).page_size, 200);
    assert_eq!(ResultPages::new(None).page_size, UNLIMITED_PAGE_SIZE);
    assert_eq!(ResultPages::new(Some(0)).page_size, UNLIMITED_PAGE_SIZE);
}

#[test]
fn ranges_cover_every_row_once_and_stay_inside() {
    assert_eq!(pages(0, 200).range(450), 0..200);
    assert_eq!(pages(2, 200).range(450), 400..450);
    assert_eq!(pages(9, 200).range(450), 400..450);
    assert_eq!(pages(0, 200).range(0), 0..0);
    assert_eq!(pages(0, 200).count(0), 1);
    assert_eq!(pages(0, 200).count(400), 2);
}

#[test]
fn moving_past_the_end_stops_at_the_last_page() {
    let mut state = pages(0, 200);
    state.go_to(usize::MAX, 450);
    assert_eq!(state.page, 2);
}

#[test]
fn the_summary_tells_loaded_from_available() {
    assert_eq!(page_summary(pages(0, 200), 17, 17, false), "Showing 1–17 of 17 rows");
    assert_eq!(
        page_summary(pages(1, 200), 400, 400, true),
        "Showing 201–400 of 400+ rows"
    );
    assert_eq!(
        page_summary(pages(0, 200), 3, 200, true),
        "Showing 1–3 of 3 matches in 200+ loaded rows"
    );
    assert_eq!(page_summary(pages(0, 200), 0, 0, false), "No rows");
    assert_eq!(page_summary(pages(0, 200), 0, 17, false), "No match in 17 loaded rows");
}
