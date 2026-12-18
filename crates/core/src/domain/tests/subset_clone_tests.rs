use super::*;
use crate::application::sql_builder::{FilterOp, SortDir};
use crate::domain::query::CellValue;

#[test]
fn recipes_round_trip_both_formats_and_reject_ambiguous_input() {
    let mut recipe = SubsetCloneRecipe::new("customers", 50);
    recipe.filters.push(TableFilter {
        column: "created_at".into(),
        op: FilterOp::Gt,
        value: CellValue::Text("2026-01-01 00:00:00".into()),
    });
    recipe.order_by.push(SortClause {
        column: "created_at".into(),
        direction: SortDir::Desc,
    });
    recipe
        .masks
        .entry("customers".into())
        .or_default()
        .insert("token".into(), CloneMask::Hash);
    let yaml = recipe.to_yaml().unwrap();
    assert!(SubsetCloneRecipe::parse(&yaml).unwrap() == recipe);
    assert!(SubsetCloneRecipe::parse(&recipe.to_json().unwrap()).unwrap() == recipe);
    assert!(SubsetCloneRecipe::parse(&format!("{yaml}limit: 1\n")).is_err());
    assert!(SubsetCloneRecipe::parse("root: customers\nlimit: 1\nmask: []").is_err());
    assert!(SubsetCloneRecipe::parse("root: customers\nlimit: 0").is_err());
    assert_eq!(
        SubsetCloneRecipe::parse("---\nroot: customers\nlimit: 3")
            .unwrap()
            .limit,
        3
    );
}
