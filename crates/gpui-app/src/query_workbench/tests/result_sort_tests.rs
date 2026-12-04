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
