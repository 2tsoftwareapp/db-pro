use super::*;

#[test]
fn record_constraints_only_show_not_null_for_required_columns() {
    assert!(record_constraints(false, false, true).is_empty());
    assert_eq!(record_constraints(false, false, false), vec![RecordConstraint::NotNull]);
    assert_eq!(
        record_constraints(true, true, true),
        vec![RecordConstraint::PrimaryKey, RecordConstraint::ForeignKey]
    );
    assert_eq!(
        record_constraints(true, true, false),
        vec![
            RecordConstraint::PrimaryKey,
            RecordConstraint::ForeignKey,
            RecordConstraint::NotNull
        ]
    );
}
