use super::*;

#[test]
fn numbers_sort_by_value_and_nulls_stay_last() {
    let rows = ["10", "9", "", "100"]
        .iter()
        .map(|value| {
            vec![if value.is_empty() {
                UiCell::Null
            } else {
                UiCell::Number((*value).to_owned())
            }]
        })
        .collect::<Vec<_>>();
    assert_eq!(sorted_order(&rows, 0, false), [1, 0, 3, 2]);
    assert_eq!(sorted_order(&rows, 0, true), [3, 0, 1, 2]);
}

/// Timing probe, not a pass/fail check. Run with `cargo test --release -- --ignored perf_ --nocapture`.
#[test]
#[ignore]
fn perf_sorted_order() {
    for rows in [1_000usize, 100_000] {
        let data = (0..rows)
            .map(|i| vec![UiCell::Number(((i * 7919) % rows).to_string())])
            .collect::<Vec<_>>();
        let start = std::time::Instant::now();
        std::hint::black_box(sorted_order(&data, 0, false));
        println!("sort {rows} numeric rows: {:?}", start.elapsed());
    }
}
